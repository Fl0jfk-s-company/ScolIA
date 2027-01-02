//! Écran des paiements fournisseurs (CG-W4) : factures à payer, lots de virement, double validation, fichier SEPA, remise.

use ent_types::comptabilite_achats::LotDetailDto;
use ent_web_ui::{
    Alerte, Badge, Bouton, Case, ChampTexte, EnTetePage, EtatVide, Niveau, Squelette, Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use super::modele::*;
use crate::modules::comptabilite_achats::ActionMotif;
use crate::modules::finances::modele::lien_telechargement;
use crate::noyau::confirmer_passkey::ConfirmerParPasskey;
use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

#[component]
pub fn PagePaiements() -> impl IntoView {
    let moteur = use_droits_moteur();
    let choisi = RwSignal::new(None::<Uuid>);
    // Le lien du fichier survit au rechargement du lot qui suit sa génération.
    let fichier = RwSignal::new(None::<(String, String)>);
    let emetteur = LocalResource::new(|| async { session::client().cg_emetteur().await });
    let a_payer = LocalResource::new(|| async { session::client().cg_a_payer(None).await });
    let lots = LocalResource::new(|| async { session::client().cg_lots(None).await });
    let detail = LocalResource::new(move || {
        let id = choisi.get();
        async move {
            match id {
                Some(id) => session::client().cg_lot(id).await.map(Some),
                None => Ok(None),
            }
        }
    });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| {
        emetteur.refetch();
        a_payer.refetch();
        lots.refetch();
        detail.refetch();
    }));
    view! {
        <Title text="Paiements fournisseurs"/>
        <EnTetePage
            surtitre="Comptabilité".to_string()
            titre="Paiements fournisseurs".to_string()
            sous_titre="Un lot se prépare, se valide (à deux au-delà du seuil, avec votre mot de passe), génère un fichier de virement, puis se constate remis à la banque. Un fichier généré n'est jamais « payé ».".to_string()
        />
        <RetourEcriture ecriture=ecriture/>
        <section aria-labelledby="pf-emetteur">
            <h2 id="pf-emetteur" class="vs-section-titre">"Compte émetteur"</h2>
            {move || match emetteur.get() {
                None => view! { <Squelette lignes=1 libelle="Chargement du compte émetteur…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| emetteur.refetch())/> }.into_any(),
                Some(Ok(None)) => view! { <Alerte niveau=Niveau::Avertissement titre="Aucun compte émetteur défini : aucun lot ne peut être généré."/> }.into_any(),
                Some(Ok(Some(e))) => view! { <p>{format!("{} — {}", e.libelle, e.iban_masque)}</p> }.into_any(),
            }}
            {move || moteur.get().a("comptabilite.parametrer").then(|| view! { <DefinirEmetteur ecriture=ecriture/> })}
        </section>
        {move || moteur.get().a("paiements_fournisseurs.preparer").then(|| view! { <Preparer a_payer=a_payer ecriture=ecriture/> })}
        <section aria-labelledby="pf-lots">
            <h2 id="pf-lots" class="vs-section-titre">"Lots de paiement"</h2>
            {move || match lots.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement des lots…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| lots.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun lot" message="Cochez des factures à payer pour préparer le premier."/> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="voy-liste voy-liste--simple">
                        {l.into_iter().map(|x| {
                            let (id, texte, etat, ton) = (x.id, phrase_lot(&x), libelle_etat_lot(&x.etat), ton_lot(&x.etat));
                            view! {
                                <li class="voy-ligne">
                                    <span>{texte}</span>
                                    <Badge libelle=etat ton=ton/>
                                    <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| { fichier.set(None); choisi.set(Some(id)) })>"Ouvrir"</Bouton>
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
        </section>
        {move || match detail.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement du lot…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| detail.refetch())/> }.into_any(),
            Some(Ok(None)) => ().into_any(),
            Some(Ok(Some(d))) => view! { <DetailLot detail=d fichier=fichier ecriture=ecriture/> }.into_any(),
        }}
    }
}

#[component]
fn DefinirEmetteur(ecriture: Ecriture) -> impl IntoView {
    let libelle = RwSignal::new(String::new());
    let titulaire = RwSignal::new(String::new());
    let iban = RwSignal::new(String::new());
    let bic = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    view! {
        <details>
            <summary>"Définir le compte émetteur"</summary>
            <p class="texte-attenue">"Le compte de l'établissement qui paie les fournisseurs. L'IBAN est chiffré et ne se réaffiche que masqué. Il ne se change pas tant qu'un lot est en cours. Le changement est tracé au journal."</p>
            <ChampTexte id="pf-em-libelle" libelle="Nom du compte" valeur=libelle/>
            <ChampTexte id="pf-em-titulaire" libelle="Titulaire" valeur=titulaire/>
            <ChampTexte id="pf-em-iban" libelle="IBAN" valeur=iban/>
            <ChampTexte id="pf-em-bic" libelle="BIC (facultatif)" valeur=bic/>
            {move || erreur.get().map(|m| view! { <p class="champ-erreur" role="alert">{m}</p> })}
            <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                match composer_emetteur(&libelle.get_untracked(), &titulaire.get_untracked(), &iban.get_untracked(), &bic.get_untracked()) {
                    Err(m) => erreur.set(Some(m)),
                    Ok(b) => {
                        erreur.set(None);
                        ecriture.lancer(async move {
                            let e = session::client().cg_definir_emetteur(&b).await?;
                            iban.set(String::new());
                            bic.set(String::new());
                            Ok(format!("Compte émetteur enregistré : {}.", e.iban_masque))
                        })
                    }
                }
            })>"Enregistrer le compte émetteur"</Bouton>
        </details>
    }
}

#[component]
fn Preparer(
    a_payer: LocalResource<
        Result<Vec<ent_types::comptabilite_achats::FacturePayableDto>, ent_web_api::ApiError>,
    >,
    ecriture: Ecriture,
) -> impl IntoView {
    let cochees = RwSignal::new(Vec::<Uuid>::new());
    let date = RwSignal::new(String::new());
    let horizon = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    view! {
        <section aria-labelledby="pf-a-payer">
            <h2 id="pf-a-payer" class="vs-section-titre">"Factures à payer"</h2>
            <p class="texte-attenue">"Seules les factures dont le fournisseur a un IBAN validé hors carence peuvent entrer dans un lot ; les autres sont listées avec la raison. Une facture à échéance lointaine apparaît à l'approche de son échéance."</p>
            {move || match a_payer.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement des factures à payer…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| a_payer.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <p class="texte-attenue">"Aucune facture à payer dans l'horizon."</p> }.into_any(),
                Some(Ok(l)) => {
                    cochees.set(Vec::new());
                    view! {
                        <ul class="voy-liste voy-liste--simple">
                            {l.into_iter().map(|f| {
                                let (id, texte, payable) = (f.facture_id, phrase_a_payer(&f), f.payable);
                                let coche = RwSignal::new(false);
                                Effect::new(move |_| {
                                    let c = coche.get();
                                    cochees.update(|v| {
                                        v.retain(|x| *x != id);
                                        if c { v.push(id); }
                                    });
                                });
                                view! {
                                    <li class="voy-ligne">
                                        {if payable {
                                            view! { <Case id=format!("pf-f-{id}") libelle=texte coche=coche/> }.into_any()
                                        } else {
                                            view! { <span>{texte}</span> }.into_any()
                                        }}
                                    </li>
                                }
                            }).collect_view()}
                        </ul>
                    }.into_any()
                }
            }}
            <ChampTexte id="pf-date" libelle="Date d'exécution (jour ouvré, facultatif)" valeur=date genre="date"/>
            <ChampTexte id="pf-horizon" libelle="Horizon pour ce lot (jours, facultatif)" valeur=horizon inputmode="numeric"/>
            {move || erreur.get().map(|m| view! { <p class="champ-erreur" role="alert">{m}</p> })}
            <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                match composer_preparation(&date.get_untracked(), &horizon.get_untracked(), &cochees.get_untracked()) {
                    Err(m) => erreur.set(Some(m)),
                    Ok(b) => {
                        erreur.set(None);
                        ecriture.lancer(async move {
                            let l = session::client().cg_preparer_lot(&b).await?;
                            Ok(format!("Lot {} préparé en brouillon.", l.lot.numero))
                        })
                    }
                }
            })>"Préparer un lot"</Bouton>
        </section>
    }
}

#[component]
fn DetailLot(
    detail: LotDetailDto,
    fichier: RwSignal<Option<(String, String)>>,
    ecriture: Ecriture,
) -> impl IntoView {
    let moteur = use_droits_moteur();
    let l = detail.lot.clone();
    let id = l.id;
    let etat = l.etat.clone();
    let actions = actions_lot(&etat);
    let reference = RwSignal::new(String::new());
    let mot_de_passe = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    view! {
        <section aria-labelledby="pf-detail">
            <h2 id="pf-detail" class="vs-section-titre">{format!("Lot {}", l.numero)}</h2>
            <p>{phrase_lot(&l)}</p>
            <p class="texte-attenue">{format!("Compte émetteur : {} — {}.", l.emetteur_libelle, l.emetteur_iban_masque)}</p>
            {l.annule_motif.clone().map(|m| view! { <p>{format!("Annulé : {m}")}</p> })}
            {l.valide_1_le.filter(|_| l.etat == "a_valider").map(|le| view! {
                <p role="status">{format!("Première validation enregistrée le {} : il faut encore la validation d'une autre personne habilitée à voter le budget.", crate::noyau::temps::date_heure_phrase(le))}</p>
            })}
            {l.reference_remise.clone().map(|r| view! { <p>{format!("Remise constatée, référence {r}.")}</p> })}
            <ul class="voy-liste voy-liste--simple">
                {detail.lignes.iter().map(|x| view! { <li class="voy-ligne">{phrase_ligne_lot(x)}</li> }).collect_view()}
            </ul>
            {(detail.nb_paiements_comptabilises > 0).then(|| view! { <p>{format!("{} paiement(s) comptabilisé(s).", detail.nb_paiements_comptabilises)}</p> })}
            {move || erreur.get().map(|m| view! { <p class="champ-erreur" role="alert">{m}</p> })}
            <div class="voy-ligne">
                {actions.iter().map(|a| {
                    let a: &'static str = a;
                    let libelle = libelle_action_lot(a);
                    let droits = droits_action_lot(a);
                    move || { let mo = moteur.get(); droits.iter().any(|d| mo.a(d)) }.then(|| match a {
                        "annuler" => view! {
                            <ActionMotif id=format!("pf-annuler-{id}") libelle_bouton=libelle libelle_motif="Motif de l'annulation" ecriture=ecriture
                                action=Callback::new(move |m: String| {
                                    ecriture.lancer(async move {
                                        session::client().cg_annuler_lot(id, Some(m)).await?;
                                        Ok("Lot annulé.".to_string())
                                    })
                                })/>
                        }.into_any(),
                        "valider" => view! {
                            <details>
                                <summary>{libelle}</summary>
                                <ChampTexte id=format!("pf-mdp-{id}") libelle="Votre mot de passe (validation sensible)" valeur=mot_de_passe genre="password" autocomplete="current-password"/>
                                <ConfirmerParPasskey champ=mot_de_passe/>
                                <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                    let m = mot_de_passe.get_untracked();
                                    if let Err(e) = mot_de_passe_saisi(&m) {
                                        erreur.set(Some(e));
                                        return;
                                    }
                                    erreur.set(None);
                                    mot_de_passe.set(String::new());
                                    ecriture.lancer(async move {
                                        session::client().cg_valider_lot(id, m).await?;
                                        Ok("Validation enregistrée.".to_string())
                                    })
                                })>{libelle}</Bouton>
                            </details>
                        }.into_any(),
                        "soumettre" => view! {
                            <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                ecriture.lancer(async move {
                                    session::client().cg_soumettre_lot(id).await?;
                                    Ok("Lot soumis à validation.".to_string())
                                })
                            })>{libelle}</Bouton>
                        }.into_any(),
                        "fichier" => view! {
                            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                ecriture.lancer(async move {
                                    let f = session::client().cg_fichier_lot(id).await?;
                                    let lien = lien_telechargement(&f.contenu, "application/xml");
                                    let nom = nom_fichier_virement(&f);
                                    fichier.set(Some((lien, nom)));
                                    Ok("Fichier de virement prêt : le lot n'est pas payé tant que la remise n'est pas constatée.".to_string())
                                })
                            })>{libelle}</Bouton>
                        }.into_any(),
                        _ => view! {
                            <details>
                                <summary>{libelle}</summary>
                                <ChampTexte id=format!("pf-ref-{id}") libelle="Référence de la remise (facultatif)" valeur=reference/>
                                <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                    let r = Some(reference.get_untracked().trim().to_string()).filter(|r| !r.is_empty());
                                    ecriture.lancer(async move {
                                        session::client().cg_remettre_lot(id, r).await?;
                                        Ok("Remise constatée : les paiements sont comptabilisés.".to_string())
                                    })
                                })>"Constater la remise"</Bouton>
                            </details>
                        }.into_any(),
                    })
                }).collect_view()}
            </div>
            {move || fichier.get().map(|(lien, nom)| view! {
                <p><a href=lien download=nom>"Enregistrer le fichier de virement"</a></p>
            })}
        </section>
    }
}
