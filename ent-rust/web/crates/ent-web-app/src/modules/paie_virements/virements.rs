//! IBAN à valider (`paie.iban.valider`) et virement des nets (`paie.payer`).

use ent_types::paie_virements::*;
use ent_web_ui::{AccesRefuse, Bouton, ChampTexte, EnTetePage, EtatVide, Squelette, Variante};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use super::modele::{euros, libelle_etat, libelle_motif};
use crate::modules::finances::modele::lien_telechargement;
use crate::noyau::coquille::{use_droits, use_droits_moteur};
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

#[component]
pub fn PageVirementsPaie() -> impl IntoView {
    let droits = use_droits();
    let moteur = use_droits_moteur();
    // Partagé : un IBAN validé change la liste des nets à virer.
    let version = RwSignal::new(0u32);
    view! {
        <Title text="Virement des salaires"/>
        <EnTetePage
            surtitre="Paie".to_string()
            titre="Virement des salaires".to_string()
            sous_titre="Valider les IBAN, préparer le fichier des nets, le faire valider par une autre personne.".to_string()
        />
        {move || {
            let m = moteur.get();
            if droits.get().personnel && (m.a("paie.payer") || m.a("paie.iban.valider")) {
                view! {
                    {m.a("paie.iban.valider").then(|| view! { <Ibans version=version/> })}
                    {m.a("paie.payer").then(|| view! {
                        <Virements version=version peut_fichier=m.a("paie.calculer") peut_ecriture=m.a("comptabilite.saisir")/>
                    })}
                }.into_any()
            } else {
                view! { <AccesRefuse message="Cette page est réservée à qui paie les salaires ou valide les IBAN."/> }.into_any()
            }
        }}
    }
}

#[component]
fn Ibans(version: RwSignal<u32>) -> impl IntoView {
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let liste = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().rh_ibans_a_valider().await }
    });
    let clair = RwSignal::new(None::<(Uuid, String)>);
    view! {
        <section class="rhe-section" aria-labelledby="pv-iban">
            <h2 id="pv-iban" class="vs-section-titre">"IBAN à valider"</h2>
            <RetourEcriture ecriture=ecriture/>
            {move || match liste.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement des demandes…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucune demande" message="Aucun changement d'IBAN n'attend."/> }.into_any(),
                Some(Ok(l)) => view! {
                    <p>"Comparez avec le relevé d'identité bancaire, et confirmez la demande auprès du salarié par un canal que vous connaissez déjà."</p>
                    <ul class="rhe-liste">
                        {l.into_iter().map(|d| ligne_iban(d, ecriture, clair)).collect_view()}
                    </ul>
                }.into_any(),
            }}
        </section>
    }
}

fn ligne_iban(
    d: IbanAValiderDto,
    ecriture: Ecriture,
    clair: RwSignal<Option<(Uuid, String)>>,
) -> impl IntoView {
    let id = d.id;
    let decider = move |accepter: bool, motif: Option<&'static str>| {
        ecriture.lancer(async move {
            session::client()
                .rh_decider_iban_demande(id, accepter, motif)
                .await?;
            clair.set(None);
            Ok(if accepter {
                "IBAN validé : le salarié en est averti.".to_string()
            } else {
                "Demande refusée.".to_string()
            })
        });
    };
    view! {
        <li class="rhe-ligne">
            <strong>{d.salarie_nom.clone()}</strong>
            <span>{format!("demandé : {}", d.iban_masque)}</span>
            <span class="texte-attenue">{format!(
                "actuel : {} ; demandé {}",
                d.iban_actuel_masque.clone().unwrap_or_else(|| "aucun".into()),
                if d.par_le_salarie { "par le salarié" } else { "par un gestionnaire" },
            )}</span>
            {move || clair.get().filter(|c| c.0 == id).map(|c| view! { <code>{c.1}</code> })}
            <Bouton variante=Variante::Discret on_click=Callback::new(move |_| {
                ecriture.lancer(async move {
                    let v = session::client().rh_lire_iban_demande(id).await?;
                    clair.set(Some((id, v.valeur)));
                    Ok("IBAN affiché (consultation enregistrée).".to_string())
                });
            })>"Afficher l'IBAN"</Bouton>
            <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| decider(true, None))>"Valider"</Bouton>
            <details>
                <summary>"Refuser"</summary>
                <Bouton variante=Variante::Discret on_click=Callback::new(move |_| decider(false, Some("iban_illisible")))>"IBAN illisible"</Bouton>
                <Bouton variante=Variante::Discret on_click=Callback::new(move |_| decider(false, Some("titulaire_different")))>"Titulaire différent"</Bouton>
                <Bouton variante=Variante::Discret on_click=Callback::new(move |_| decider(false, Some("piece_manquante")))>"Pièce manquante"</Bouton>
                <Bouton variante=Variante::Discret on_click=Callback::new(move |_| decider(false, Some("autre")))>"Autre motif"</Bouton>
            </details>
        </li>
    }
}

#[component]
fn Virements(version: RwSignal<u32>, peut_fichier: bool, peut_ecriture: bool) -> impl IntoView {
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let vue = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().paie_virements_nets().await }
    });
    let fichier = RwSignal::new(None::<(String, String)>);
    view! {
        <section class="rhe-section" aria-labelledby="pv-nets">
            <h2 id="pv-nets" class="vs-section-titre">"Nets à virer"</h2>
            <RetourEcriture ecriture=ecriture/>
            {move || fichier.get().map(|(lien, nom)| view! {
                <p><a href=lien download=nom>"Enregistrer le fichier de virement"</a>
                " : à déposer vous-même sur le site de la banque, rien n'est envoyé."</p>
            })}
            {move || match vue.get() {
                None => view! { <Squelette lignes=4 libelle="Chargement des virements…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| vue.refetch())/> }.into_any(),
                Some(Ok(v)) => view! {
                    {if v.calculs.is_empty() {
                        view! { <EtatVide titre="Rien à virer" message="Aucun calcul validé n'a de net restant à payer."/> }.into_any()
                    } else {
                        v.calculs.into_iter().map(|c| bloc_calcul(c, ecriture)).collect_view().into_any()
                    }}
                    <h3>"Lots"</h3>
                    {if v.lots.is_empty() {
                        view! { <EtatVide titre="Aucun lot" message="Préparez le premier lot depuis un calcul validé."/> }.into_any()
                    } else {
                        view! {
                            <ul class="rhe-liste">
                                {v.lots.into_iter().map(|l| ligne_lot(l, ecriture, fichier, peut_fichier, peut_ecriture)).collect_view()}
                            </ul>
                        }.into_any()
                    }}
                }.into_any(),
            }}
        </section>
    }
}

fn bloc_calcul(c: CalculAPayerDto, ecriture: Ecriture) -> impl IntoView {
    let id = c.calcul_id;
    let date = RwSignal::new(String::new());
    let titre = format!("{:02}/{} · {}", c.mois, c.annee, c.employeur);
    let total = format!(
        "{} virement(s), {}",
        c.a_payer.len(),
        euros(c.total_centimes)
    );
    let payable = !c.a_payer.is_empty();
    let preparer = Callback::new(move |_| {
        let d = date.get_untracked();
        ecriture.lancer(async move {
            let date_execution = if d.is_empty() {
                None
            } else {
                Some(
                    d.parse()
                        .map_err(|_| ent_web_api::ApiError::Invalide("Date invalide.".into()))?,
                )
            };
            session::client()
                .paie_lot_nets_preparer(&PreparerLotNetsBody {
                    calcul_id: id,
                    date_execution,
                })
                .await?;
            Ok("Lot préparé : une autre personne doit le valider.".to_string())
        });
    });
    view! {
        <section class="rhe-preuve">
            <strong>{titre}</strong>
            <span>{total}</span>
            {(!c.ecartes.is_empty()).then(|| view! {
                <div role="alert">
                    <p><strong>"Écartés du lot"</strong></p>
                    <ul class="rhe-liste">
                        {c.ecartes.iter().map(|x| view! {
                            <li class="rhe-ligne">{format!("{} : {}, {}", x.salarie_nom, libelle_motif(x.motif.as_deref().unwrap_or("")), if x.motif.as_deref() == Some("net_nul") { euros(x.montant_centimes) } else { net_affiche(x.montant_centimes) })}</li>
                        }).collect_view()}
                    </ul>
                </div>
            })}
            <ul class="rhe-liste">
                {c.a_payer.iter().map(|x| view! {
                    <li class="rhe-ligne">
                        <strong>{x.salarie_nom.clone()}</strong>
                        <span>{net_affiche(x.montant_centimes)}</span>
                        <span class="texte-attenue">{x.iban_masque.clone().unwrap_or_default()}</span>
                        {x.changement_en_attente.then(|| view! { <span>"changement d'IBAN en attente : l'IBAN validé actuel serait utilisé"</span> })}
                    </li>
                }).collect_view()}
            </ul>
            {payable.then(|| view! {
                <ChampTexte id=format!("pv-date-{id}") libelle="Date d'exécution (vide : prochain jour ouvré)" valeur=date genre="date"/>
                <div class="rhe-actions">
                    <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=preparer>"Préparer le lot"</Bouton>
                </div>
            })}
        </section>
    }
}

fn ligne_lot(
    l: LotNetsDto,
    ecriture: Ecriture,
    fichier: RwSignal<Option<(String, String)>>,
    peut_fichier: bool,
    peut_ecriture: bool,
) -> impl IntoView {
    let id = l.id;
    let mdp = RwSignal::new(String::new());
    let motif = RwSignal::new(String::new());
    let non_transmis = RwSignal::new(false);
    let detail = RwSignal::new(None::<LotNetsDetailDto>);
    let etat = l.etat.clone();
    let telecharge = l.telecharge_le.is_some();
    let geste = move |chemin: &'static str, fait: &'static str| {
        ecriture.lancer(async move {
            session::client().paie_lot_nets_geste(id, chemin).await?;
            Ok(fait.to_string())
        });
    };
    view! {
        <li class="rhe-ligne">
            <strong>{format!("{} · {:02}/{} · {}", l.numero, l.mois, l.annee, l.employeur)}</strong>
            <span>{format!("{} virement(s), {}", l.nb_paiements, euros(l.total_centimes))}</span>
            <span role="status">{libelle_etat(&l.etat)}</span>
            {l.annule_motif.clone().map(|m| view! { <span class="texte-attenue">{m}</span> })}
            <Bouton variante=Variante::Discret on_click=Callback::new(move |_| {
                ecriture.lancer(async move {
                    detail.set(Some(session::client().paie_lot_nets(id).await?));
                    Ok("Détail affiché.".to_string())
                });
            })>"Voir le détail"</Bouton>
            {move || detail.get().map(|d| view! {
                <ul class="rhe-liste">
                    {d.lignes.into_iter().map(|x| view! {
                        <li class="rhe-ligne">{format!("{} : {} ({})", x.salarie_nom, net_affiche(x.montant_centimes), x.iban_masque.unwrap_or_default())}</li>
                    }).collect_view()}
                </ul>
            })}
            {(etat == "prepare" && l.prepare_par_moi).then(|| view! {
                <span class="texte-attenue">"Vous l'avez préparé : une autre personne le valide."</span>
            })}
            {(etat == "prepare" && !l.prepare_par_moi).then(|| view! {
                <ChampTexte id=format!("pv-mdp-{id}") libelle="Votre mot de passe" valeur=mdp genre="password" autocomplete="current-password"/>
                <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                    let m = mdp.get_untracked();
                    mdp.set(String::new());
                    ecriture.lancer(async move {
                        session::client().paie_lot_nets_valider(id, &m).await?;
                        Ok("Lot validé : le fichier de virement peut être téléchargé.".to_string())
                    });
                })>"Valider le lot"</Bouton>
            })}
            {(etat == "valide" && !telecharge && !peut_fichier).then(|| view! {
                <span class="texte-attenue">"Le fichier porte le net de chacun : une personne qui établit la paie le télécharge."</span>
            })}
            {(peut_fichier && (etat == "valide" || etat == "remis")).then(|| view! {
                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                    ecriture.lancer(async move {
                        let f = session::client().paie_lot_nets_fichier(id).await?;
                        fichier.set(Some((lien_telechargement(&f.contenu, "application/xml"), f.nom)));
                        Ok("Fichier de virement prêt.".to_string())
                    });
                })>"Préparer le téléchargement"</Bouton>
            })}
            {(etat == "valide" && telecharge).then(|| view! {
                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| geste("remise", "Remise constatée."))>"Constater la remise à la banque"</Bouton>
            })}
            {(peut_ecriture && etat == "remis" && l.ecriture_id.is_none()).then(|| view! {
                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| geste("ecriture", "Écriture de paiement créée en brouillard."))>"Créer l'écriture de paiement"</Bouton>
            })}
            {(etat == "prepare" || etat == "valide").then(|| view! {
                <details>
                    <summary>"Annuler le lot"</summary>
                    <ChampTexte id=format!("pv-motif-{id}") libelle="Motif" valeur=motif requis=true/>
                    {telecharge.then(|| view! {
                        <label>
                            <input type="checkbox" prop:checked=move || non_transmis.get()
                                on:change=move |ev| non_transmis.set(event_target_checked(&ev))/>
                            " Le fichier téléchargé n'a pas été transmis à la banque."
                        </label>
                    })}
                    <Bouton variante=Variante::Discret en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                        let b = AnnulerLotNetsBody { motif: motif.get_untracked(), confirme_non_transmis: non_transmis.get_untracked() };
                        ecriture.lancer(async move {
                            session::client().paie_lot_nets_annuler(id, &b).await?;
                            Ok("Lot annulé : ses bulletins redeviennent payables.".to_string())
                        });
                    })>"Confirmer l'annulation"</Bouton>
                </details>
            })}
        </li>
    }
}

/// Un montant à zéro est un montant réservé : le serveur le retire à qui n'établit pas la paie (R-RH58).
fn net_affiche(centimes: i64) -> String {
    if centimes == 0 {
        "montant réservé à la paie".to_string()
    } else {
        euros(centimes)
    }
}
