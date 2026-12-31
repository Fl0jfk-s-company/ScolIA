//! Espace famille des finances (`/web/mes-factures`, FIN-17) : comptes des foyers
//! dont la personne connectée est **payeuse** (lien actif). Pièces émises seulement,
//! échéancier, solde, IBAN masqué. Le paiement en ligne n'est pas proposé tant que
//! la décision Q5 n'est pas prise : l'écran affiche le message du serveur.

use ent_web_api::types_finances::{CompteFoyerDto, ReleveSimplifieDto};
use ent_web_api::types_finances_auto::AccordCreditBody;
use ent_web_api::ApiError;
use ent_web_ui::{
    AccesRefuse, Alerte, Badge, Bouton, EnTetePage, EtatVide, Niveau, Squelette, Taille, Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;

use super::modele::{euros, libelle_mode, libelle_statut, pastille_echeance, ton_statut};
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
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
        <p><a href="/web/suivi/aides">"Une difficulté pour payer ? Demander une aide"</a></p>
        <p><a href="/web/mes-mandats">"Gérer mes mandats de prélèvement"</a></p>
        <p><a href="/web/repartition-payeurs">"Changements de payeur à accepter"</a></p>
        <AccordCredit/>
        <p><a href="/web/mes-recus">"Mes reçus et quittances"</a></p>
        <p><a href="/web/mes-attestations">"Mes attestations de paiement"</a></p>
        <p><a href="/web/mon-porte-monnaie">"Porte-monnaie de cantine"</a></p>
        <p><a href="/web/mes-prelevements">"Voir mes prélèvements annoncés"</a></p>
        {move || match espace.get() {
            None => view! { <Squelette lignes=5 libelle="Chargement de vos factures…"/> }.into_any(),
            Some(Err(ApiError::Interdit(_))) => view! { <AccesRefuse message="Cet espace est réservé aux responsables payeurs."/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=recharger/> }.into_any(),
            Some(Ok(e)) if e.comptes.is_empty() && e.releve_informatif.is_empty() => view! {
                <EtatVide titre="Aucun compte" message="Vous n'êtes désigné comme payeur pour aucun élève de l'établissement."/>
            }.into_any(),
            Some(Ok(e)) => view! {
                {e.paiement_en_ligne.map(|p| view! { <Alerte niveau=Niveau::Info titre=p.message/> })}
                {e.comptes.into_iter().map(|c| {
                    let releve = e.releves.iter().find(|r| r.foyer_id == c.foyer_id).cloned();
                    view! { <Compte compte=c releve=releve/> }
                }).collect_view()}
                <super::detail::Totaux titre="Par enfant" lignes=e.par_enfant/>
                <super::detail::Totaux titre="Frais de vos enfants, pour information" lignes=e.releve_informatif/>
                <super::detail::MesQuestions/>
            }.into_any(),
        }}
    }
}

/// Quand l'établissement le demande, le foyer dit s'il accepte que son avance soit déduite de ses factures.
#[component]
fn AccordCredit() -> impl IntoView {
    let accords = LocalResource::new(|| async { session::client().mes_accords_credit().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| accords.refetch()));
    view! {
        <RetourEcriture ecriture=ecriture/>
        {move || match accords.get() {
            Some(Ok(l)) if l.iter().any(|a| a.demande) => view! {
                <section class="pile carte" aria-labelledby="fam-accord">
                    <h2 id="fam-accord">"Mes avances"</h2>
                    <p>"Avec votre accord, une somme payée d'avance est déduite de vos prochaines factures."</p>
                    {l.into_iter().filter(|a| a.demande).map(|a| {
                        let (foyer_id, donne) = (a.foyer_id, a.donne);
                        view! {
                            <p>{a.foyer.clone()}" : "{if donne { "accord donné" } else { "pas d'accord" }}" "
                                <Bouton taille=Taille::Compacte variante=Variante::Secondaire on_click=Callback::new(move |_| {
                                    ecriture.lancer(async move {
                                        session::client().donner_mon_accord_credit(&AccordCreditBody { foyer_id, donne: !donne }).await?;
                                        Ok(if donne { "Accord retiré." } else { "Accord enregistré." }.to_string())
                                    });
                                })>{if donne { "Retirer mon accord" } else { "Donner mon accord" }}</Bouton>
                            </p>
                        }
                    }).collect_view()}
                </section>
            }.into_any(),
            _ => ().into_any(),
        }}
    }
}

fn phrase_du(r: &ReleveSimplifieDto) -> String {
    if r.du_centimes <= 0 {
        return "Rien à payer pour le moment.".to_string();
    }
    let mut p = format!("À payer : {}", euros(r.du_centimes));
    if r.en_retard_centimes > 0 {
        p.push_str(&format!(", dont {} en retard", euros(r.en_retard_centimes)));
    }
    if let Some(d) = r.prochaine_date {
        p.push_str(&format!(
            ". Prochaine échéance le {} : {}",
            d.format("%d/%m/%Y"),
            euros(r.prochaine_centimes)
        ));
    }
    p.push('.');
    p
}

/// L'essentiel en mots simples : combien, quand, comment, qui appeler.
#[component]
fn EnBref(releve: ReleveSimplifieDto) -> impl IntoView {
    view! {
        <div class="pile">
            <p><strong>{phrase_du(&releve)}</strong></p>
            {(releve.du_centimes > 0).then(|| view! { <p>{releve.comment_payer.clone()}</p> })}
            {(!releve.contact.is_empty()).then(|| view! { <p>"Une question ? "{releve.contact.clone()}</p> })}
        </div>
    }
}

#[component]
fn Compte(compte: CompteFoyerDto, releve: Option<ReleveSimplifieDto>) -> impl IntoView {
    let titre_id = format!("fam-compte-{}", compte.foyer_id.simple());
    let titre_ref = titre_id.clone();
    view! {
        <section class="pile carte" aria-labelledby=titre_ref>
            <h2 id=titre_id>{compte.foyer.clone()}</h2>
            {releve.map(|r| view! { <EnBref releve=r/> })}
            <p class="fin-solde">
                <span>"Reste à payer : "<strong>{euros(compte.solde_centimes)}</strong></span>
                {(compte.credit_centimes > 0).then(|| view! { <span>"Crédit en votre faveur : "<strong>{euros(compte.credit_centimes)}</strong></span> })}
                <span>{libelle_mode(&compte.mode_paiement)}</span>
            </p>
            {compte.soldes_comptabilite.iter().map(|s| view! { <p>{super::modele::phrase_solde_comptabilite(s)}</p> }).collect_view()}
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
                            {compte.echeances.iter().map(|e| {
                                let (libelle, ton) = pastille_echeance(&e.echeance);
                                view! {
                                <tr>
                                    <th scope="row">{e.echeance.date_echeance.format("%d/%m/%Y").to_string()}</th>
                                    <td>{e.facture_numero.clone()}</td>
                                    <td class="fin-nombre">{euros(e.echeance.montant_centimes)}</td>
                                    <td><Badge libelle=libelle ton=ton/></td>
                                </tr>
                            }
                            }).collect_view()}
                        </tbody>
                    </table></div>
                }.into_any()
            }}
            <div class="fin-defilement"><table class="fin-tableau">
                <caption>"Factures et avoirs"</caption>
                <thead><tr><th scope="col">"Pièce"</th><th scope="col">"Libellé"</th><th scope="col">"Montant"</th><th scope="col">"Reste"</th><th scope="col">"État"</th><th scope="col">"Document"</th></tr></thead>
                <tbody>
                    {compte.factures.iter().map(|f| view! {
                        <tr>
                            <th scope="row">{f.numero.clone()}</th>
                            <td>{f.libelle.clone()}</td>
                            <td class="fin-nombre">{euros(f.total_centimes)}</td>
                            <td class="fin-nombre">{euros(f.reste_centimes)}</td>
                            <td><Badge libelle=libelle_statut(&f.statut, &f.type_piece) ton=ton_statut(&f.statut)/></td>
                            <td>{(f.statut != "brouillon").then(|| view! {
                                <a href=format!("/web/api/facturation/factures/{}/pdf", f.id) download=format!("facture-{}.pdf", f.numero)
                                    aria-label=format!("Télécharger {} en PDF", f.numero)>"Télécharger (PDF)"</a>
                            })}</td>
                        </tr>
                    }).collect_view()}
                </tbody>
            </table></div>
            <super::detail::Pieces factures=compte.factures.clone()/>
        </section>
    }
}
