//! Espace famille des finances (`/web/mes-factures`, FIN-17) : comptes des foyers
//! dont la personne connectée est **payeuse** (lien actif). Pièces émises seulement,
//! échéancier, solde, IBAN masqué. Le paiement en ligne n'est pas proposé tant que
//! la décision Q5 n'est pas prise : l'écran affiche le message du serveur.

use ent_web_api::types_finances::CompteFoyerDto;
use ent_web_api::ApiError;
use ent_web_ui::{AccesRefuse, Alerte, Badge, EnTetePage, EtatVide, Niveau, Squelette};
use leptos::prelude::*;
use leptos_meta::Title;
use leptos_router::hooks::use_params_map;
use uuid::Uuid;

use super::modele::{
    annees_proposees, euros, libelle_echeance, libelle_mode, libelle_moyen, libelle_statut,
    periode_annee, ton_echeance, ton_statut,
};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

#[component]
pub fn PageFinancesFamille() -> impl IntoView {
    let espace = LocalResource::new(|| async { session::client().finances_famille().await });
    let recharger = Callback::new(move |_| espace.refetch());
    view! {
        <Title text="Factures"/>
        <EnTetePage titre="Factures et paiements" sous_titre="Les comptes dont vous êtes payeur dans l'établissement".to_string()/>
        <p><a href="/web/mes-bourses">"Voir les bourses de mes enfants"</a></p>
        <p><a href="/web/mes-mandats">"Gérer mes mandats de prélèvement"</a></p>
        {move || match espace.get() {
            None => view! { <Squelette lignes=5 libelle="Chargement de vos factures…"/> }.into_any(),
            Some(Err(ApiError::Interdit(_))) => view! { <AccesRefuse message="Cet espace est réservé aux responsables payeurs."/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=recharger/> }.into_any(),
            Some(Ok(e)) if e.comptes.is_empty() => view! {
                <EtatVide titre="Aucun compte" message="Vous n'êtes désigné comme payeur pour aucun élève de l'établissement."/>
            }.into_any(),
            Some(Ok(e)) => view! {
                {e.paiement_en_ligne.map(|p| view! { <Alerte niveau=Niveau::Info titre=p.message/> })}
                {e.comptes.into_iter().map(|c| view! { <Compte compte=c/> }).collect_view()}
            }.into_any(),
        }}
    }
}

#[component]
fn Compte(compte: CompteFoyerDto) -> impl IntoView {
    let titre_id = format!("fam-compte-{}", compte.foyer_id.simple());
    let titre_ref = titre_id.clone();
    view! {
        <section class="pile carte" aria-labelledby=titre_ref>
            <h2 id=titre_id>{compte.foyer.clone()}</h2>
            <p><a href=format!("/web/mes-factures/paiements/{}", compte.foyer_id)>"Mes reçus et attestation de paiement"</a></p>
            <p class="fin-solde">
                <span>"Reste à payer : "<strong>{euros(compte.solde_centimes)}</strong></span>
                {(compte.credit_centimes > 0).then(|| view! { <span>"Crédit en votre faveur : "<strong>{euros(compte.credit_centimes)}</strong></span> })}
                <span>{libelle_mode(&compte.mode_paiement)}</span>
            </p>
            {(!compte.mandats.is_empty()).then(|| view! {
                <ul aria-label="Mandats de prélèvement">
                    {compte.mandats.iter().map(|m| view! {
                        <li>{format!("Mandat {} — {} — {}", m.rum, m.iban_masque, if m.statut == "actif" { "actif" } else { "révoqué" })}</li>
                    }).collect_view()}
                </ul>
            })}
            {if compte.echeances.is_empty() {
                view! { <p>"Aucune échéance."</p> }.into_any()
            } else {
                view! {
                    <div class="fin-defilement"><table class="fin-tableau">
                        <caption>"Échéancier"</caption>
                        <thead><tr><th scope="col">"Date"</th><th scope="col">"Facture"</th><th scope="col">"Montant"</th><th scope="col">"État"</th></tr></thead>
                        <tbody>
                            {compte.echeances.iter().map(|e| view! {
                                <tr>
                                    <th scope="row">{e.echeance.date_echeance.format("%d/%m/%Y").to_string()}</th>
                                    <td>{e.facture_numero.clone()}</td>
                                    <td class="fin-nombre">{euros(e.echeance.montant_centimes)}</td>
                                    <td><Badge libelle=libelle_echeance(&e.echeance.etat) ton=ton_echeance(&e.echeance.etat)/></td>
                                </tr>
                            }).collect_view()}
                        </tbody>
                    </table></div>
                }.into_any()
            }}
            <div class="fin-defilement"><table class="fin-tableau">
                <caption>"Factures et avoirs"</caption>
                <thead><tr><th scope="col">"Pièce"</th><th scope="col">"Libellé"</th><th scope="col">"Montant"</th><th scope="col">"Reste"</th><th scope="col">"État"</th></tr></thead>
                <tbody>
                    {compte.factures.iter().map(|f| view! {
                        <tr>
                            <th scope="row">{f.numero.clone()}</th>
                            <td>{f.libelle.clone()}</td>
                            <td class="fin-nombre">{euros(f.total_centimes)}</td>
                            <td class="fin-nombre">{euros(f.reste_centimes)}</td>
                            <td><Badge libelle=libelle_statut(&f.statut, &f.type_piece) ton=ton_statut(&f.statut)/></td>
                        </tr>
                    }).collect_view()}
                </tbody>
            </table></div>
        </section>
    }
}

/// `/web/mes-factures/paiements/:foyer` (socle 25, P10 / P-W6) : reçus des paiements d'un foyer et attestation de
/// paiement imprimable (employeur, CE, CAF). Montants seulement ; rien n'est stocké, le serveur recalcule.
#[component]
pub fn PagePaiementsFamille() -> impl IntoView {
    let params = use_params_map();
    let foyer = move || {
        params
            .read()
            .get("foyer")
            .and_then(|s| Uuid::parse_str(&s).ok())
    };
    let espace = LocalResource::new(|| async { session::client().finances_famille().await });
    let choix = RwSignal::new(None::<String>);
    view! {
        <Title text="Reçus et attestation de paiement"/>
        <p class="sans-impression"><a href="/web/mes-factures">"← Factures et paiements"</a></p>
        {move || match (foyer(), espace.get()) {
            (_, None) => view! { <Squelette lignes=4 libelle="Chargement…"/> }.into_any(),
            (_, Some(Err(ApiError::Interdit(_)))) => view! { <AccesRefuse message="Cet espace est réservé aux responsables payeurs."/> }.into_any(),
            (_, Some(Err(e))) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| espace.refetch())/> }.into_any(),
            (None, _) => view! { <EtatVide titre="Foyer inconnu" message="Revenez à la liste de vos comptes."/> }.into_any(),
            (Some(id), Some(Ok(e))) => match e.comptes.into_iter().find(|c| c.foyer_id == id) {
                None => view! { <AccesRefuse message="Vous n'êtes pas payeur de ce foyer."/> }.into_any(),
                Some(c) => view! { <ChoixAnnee compte=c choix=choix/> }.into_any(),
            },
        }}
    }
}

#[component]
fn ChoixAnnee(compte: CompteFoyerDto, choix: RwSignal<Option<String>>) -> impl IntoView {
    let annees = annees_proposees(&compte.factures);
    if annees.is_empty() {
        return view! { <EtatVide titre="Aucun paiement" message="Aucune facture émise : il n'y a encore rien à attester."/> }.into_any();
    }
    let foyer_id = compte.foyer_id;
    let annees_liste = annees.clone();
    let courante = Memo::new(move |_| choix.get().unwrap_or_else(|| annees[0].clone()));
    let paiements = LocalResource::new(move || {
        let a = courante.get();
        async move {
            let (du, au) = periode_annee(&a)
                .ok_or_else(|| ApiError::Invalide("Année scolaire invalide.".into()))?;
            session::client().paiements_famille(foyer_id, du, au).await
        }
    });
    view! {
        <EnTetePage titre="Reçus et attestation de paiement" sous_titre=compte.foyer.clone()/>
        <div class="pile carte sans-impression">
            <label for="fam-annee">"Année scolaire"</label>
            <select id="fam-annee" on:change=move |ev| choix.set(Some(event_target_value(&ev)))>
                {annees_liste.into_iter().map(|a| {
                    let (v, sel) = (a.clone(), a == courante.get_untracked());
                    view! { <option value=v selected=sel>{a}</option> }
                }).collect_view()}
            </select>
            <p>"Pour une attestation papier, utilisez la fonction « Imprimer » de votre navigateur : seuls les montants figurent sur la page."</p>
        </div>
        {move || match paiements.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement des paiements…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| paiements.refetch())/> }.into_any(),
            Some(Ok(p)) if p.paiements.is_empty() => view! {
                <EtatVide titre="Aucun paiement" message="Aucun paiement enregistré sur cette année scolaire."/>
            }.into_any(),
            Some(Ok(p)) => view! {
                <section class="pile carte" aria-labelledby="fam-attestation">
                    <h2 id="fam-attestation">{format!("Attestation de paiement — {}", p.foyer)}</h2>
                    <p>{format!("Paiements reçus du {} au {}.", p.du.format("%d/%m/%Y"), p.au.format("%d/%m/%Y"))}</p>
                    <div class="fin-defilement"><table class="fin-tableau">
                        <caption>"Paiements"</caption>
                        <thead><tr><th scope="col">"Date"</th><th scope="col">"Pièce"</th><th scope="col">"Libellé"</th><th scope="col">"Moyen"</th><th scope="col">"Montant"</th></tr></thead>
                        <tbody>
                            {p.paiements.iter().map(|x| view! {
                                <tr>
                                    <th scope="row">{x.date.format("%d/%m/%Y").to_string()}</th>
                                    <td>{x.facture_numero.clone()}</td>
                                    <td>{x.libelle.clone()}</td>
                                    <td>{libelle_moyen(&x.moyen)}</td>
                                    <td class="fin-nombre">{euros(x.montant_centimes)}</td>
                                </tr>
                            }).collect_view()}
                        </tbody>
                        <tfoot><tr><th scope="row" colspan="4">"Total payé"</th><td class="fin-nombre"><strong>{euros(p.total_centimes)}</strong></td></tr></tfoot>
                    </table></div>
                </section>
            }.into_any(),
        }}
    }.into_any()
}
