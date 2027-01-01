//! Journal financier et quota du guichet : `/web/journal-financier`. Le journal est en ajout seul : chaque geste du guichet,
//! des désignations de payeur, des conséquences et des prises en charge y laisse une ligne (date, casquette, geste, montant,
//! motif). Qui voit quoi est décidé par le serveur : `facturation.journal` lit tout, un autre membre de la facturation ne lit
//! que ses propres gestes. Le quota du guichet (actions par agent et par jour, 1 à 1 000) se règle ici avec
//! `facturation.parametrer`.

use ent_web_api::types_finances::ProtectionCompteBody;
use ent_web_api::ApiError;
use ent_web_ui::{
    AccesRefuse, Alerte, Bouton, ChampTexte, EnTetePage, EtatVide, Niveau, Selection, Squelette,
    Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;

use super::modele::{
    euros, libelle_casquette, libelle_geste, limite_depuis, valider_quota, LIMITES_JOURNAL,
};
use crate::noyau::coquille::{use_droits, use_droits_moteur};
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::date_heure_paris;

pub const ADRESSE_JOURNAL: &str = "/web/journal-financier";

#[component]
pub fn PageJournalFinancier() -> impl IntoView {
    let droits = use_droits();
    let ctx = session::use_session();
    view! {
        <Title text="Journal financier"/>
        <EnTetePage
            surtitre="Comptabilité".to_string()
            titre="Journal financier".to_string()
            sous_titre="Les gestes du guichet, des payeurs et des prises en charge. Ajout seul : rien ne s'y efface.".to_string()
        />
        {move || match ctx.moi.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| ctx.moi.refetch())/> }.into_any(),
            Some(Ok(_)) if !droits.get().personnel => {
                view! { <AccesRefuse message="Cette page est réservée au personnel."/> }.into_any()
            }
            Some(Ok(_)) => view! { <Contenu/> }.into_any(),
        }}
    }
}

#[component]
fn Contenu() -> impl IntoView {
    let moteur = use_droits_moteur();
    let ecriture = Ecriture::nouveau(Callback::new(|_| {}));
    let limite = RwSignal::new("100".to_string());
    let iban = RwSignal::new(false);
    let liste = LocalResource::new(move || {
        let l = limite_depuis(&limite.get());
        let i = iban.get();
        async move { session::client().finances_journal(l, i).await }
    });
    let options: Vec<(String, String)> = LIMITES_JOURNAL
        .iter()
        .map(|(c, l)| ((*c).to_string(), (*l).to_string()))
        .collect();
    view! {
        <RetourEcriture ecriture=ecriture/>
        <section class="fgc-section" aria-labelledby="fgj-journal">
            <h2 id="fgj-journal" class="vs-section-titre">"Gestes enregistrés"</h2>
            <Selection id="fgj-limite" libelle="Afficher" valeur=limite options=options/>
            <label class="rangee">
                <input type="checkbox" prop:checked=move || iban.get() on:change=move |ev| iban.set(event_target_checked(&ev))/>
                "Seulement les fichiers bancaires (IBAN déchiffrés)"
            </label>
            {move || match liste.get() {
                None => view! { <Squelette lignes=4 libelle="Chargement…"/> }.into_any(),
                Some(Err(ApiError::Interdit(_))) => view! {
                    <Alerte niveau=Niveau::Info titre="Vous n'avez pas accès au journal financier."/>
                }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! {
                    <EtatVide titre="Journal vide" message="Aucun geste n'est encore enregistré."/>
                }.into_any(),
                Some(Ok(l)) => view! {
                    <table class="fgc-tableau">
                        <caption class="sr-only">"Journal financier, du plus récent au plus ancien"</caption>
                        <thead><tr>
                            <th scope="col">"Date"</th><th scope="col">"Geste"</th><th scope="col">"Casquette"</th>
                            <th scope="col">"Montant"</th><th scope="col">"Précision"</th>
                        </tr></thead>
                        <tbody>
                            {l.into_iter().map(|x| {
                                let precision = [x.motif.clone(), x.detail.clone()].into_iter().flatten().collect::<Vec<_>>().join(" · ");
                                view! {
                                    <tr>
                                        <td>{date_heure_paris(x.le)}</td>
                                        <td>{libelle_geste(&x.action)}</td>
                                        <td>{libelle_casquette(&x.casquette)}</td>
                                        <td>{x.montant_centimes.map(euros).unwrap_or_default()}</td>
                                        <td>{precision}</td>
                                    </tr>
                                }
                            }).collect_view()}
                        </tbody>
                    </table>
                }.into_any(),
            }}
        </section>
        {move || moteur.get().a_etablissement("facturation.parametrer").then(|| view! {
            <Quota ecriture=ecriture/>
            <Protections ecriture=ecriture/>
        })}
    }
}

#[component]
fn Quota(ecriture: Ecriture) -> impl IntoView {
    let valeur = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let soumettre = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        match valider_quota(&valeur.get_untracked()) {
            Err(m) => erreur.set(Some(m)),
            Ok(n) => {
                erreur.set(None);
                ecriture.lancer(async move {
                    let v = session::client().finances_definir_quota_guichet(n).await?;
                    Ok(format!(
                        "Quota du guichet réglé à {v} actions par agent et par jour."
                    ))
                });
            }
        }
    };
    view! {
        <section class="fgc-section" aria-labelledby="fgj-quota">
            <h2 id="fgj-quota" class="vs-section-titre">"Quota du guichet"</h2>
            <p class="texte-attenue">
                "Nombre de recherches et de consultations qu'un agent peut faire par jour au guichet (30 par défaut). Il limite les consultations en série de comptes."
            </p>
            <form class="fgc-formulaire" on:submit=soumettre novalidate=true>
                <ChampTexte id="fgj-quota-valeur" libelle="Actions par agent et par jour" valeur=valeur inputmode="numeric"
                    aide="De 1 à 1 000." requis=true/>
                {move || erreur.get().map(|m| view! { <p class="fgc-erreur" role="alert">{m}</p> })}
                <div class="fgc-actions">
                    <Bouton variante=Variante::Primaire soumettre=true en_cours=ecriture.en_cours>"Enregistrer le quota"</Bouton>
                </div>
            </form>
        </section>
    }
}

/// Comptes protégés : familles du personnel d'office, et ceux que la direction désigne.
#[component]
fn Protections(ecriture: Ecriture) -> impl IntoView {
    let version = RwSignal::new(0u32);
    let compte = RwSignal::new(String::new());
    let motif = RwSignal::new(String::new());
    let etat = LocalResource::new(move || {
        version.track();
        async move { session::client().finances_protections().await }
    });
    let comptes = LocalResource::new(|| async { session::client().finances_comptes().await });
    let regler = move |b: ProtectionCompteBody| {
        ecriture.lancer(async move {
            session::client().finances_regler_protection(&b).await?;
            version.update(|v| *v += 1);
            Ok("Protection enregistrée.".to_string())
        });
    };
    let proteger = move |_| {
        let Ok(id) = compte.get_untracked().parse() else {
            return;
        };
        regler(ProtectionCompteBody {
            compte_id: Some(id),
            protege: true,
            motif: motif.get_untracked(),
            ..Default::default()
        });
    };
    view! {
        <section class="fgc-section" aria-labelledby="fgj-proteges">
            <h2 id="fgj-proteges" class="vs-section-titre">"Comptes protégés"</h2>
            <p class="texte-attenue">"Consulter un compte protégé demande un motif, enregistré ici et signalé à la direction."</p>
            {move || etat.get().map(|r| match r {
                Err(e) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| etat.refetch())/> }.into_any(),
                Ok(p) => view! {
                    <label class="rangee">
                        <input type="checkbox" prop:checked=p.familles_personnel
                            on:change=move |ev| regler(ProtectionCompteBody { familles_personnel: Some(event_target_checked(&ev)), ..Default::default() })/>
                        "Protéger d'office les familles du personnel"
                    </label>
                    <ul class="fgc-liste">
                        {p.comptes.into_iter().map(|c| {
                            let id = c.compte_id;
                            view! {
                                <li class="rangee">
                                    <span>{format!("{} : {}", c.libelle, c.motif)}</span>
                                    <Bouton variante=Variante::Secondaire
                                        on_click=Callback::new(move |_| regler(ProtectionCompteBody { compte_id: Some(id), ..Default::default() }))>"Lever"</Bouton>
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                }.into_any(),
            })}
            {move || comptes.get().and_then(|r| r.ok()).map(|l| {
                let mut options = vec![(String::new(), "Choisir un compte…".to_string())];
                options.extend(l.into_iter().map(|c| (c.id.to_string(), c.libelle_facturation)));
                view! { <Selection id="fgj-compte" libelle="Protéger un compte" valeur=compte options=options/> }
            })}
            <ChampTexte id="fgj-motif-protection" libelle="Motif de la protection" valeur=motif/>
            <Bouton variante=Variante::Secondaire on_click=Callback::new(proteger)>"Protéger"</Bouton>
        </section>
    }
}
