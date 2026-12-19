//! Porte-monnaie de cantine (socle 25, lot P9) : guichet `/web/porte-monnaie` (ouvrir, recharger, annuler une recharge, voir les
//! mouvements, fixer le prix du repas) et espace famille `/web/mon-porte-monnaie` (solde et mouvements de ses enfants ; un élève
//! ne voit que son solde). **Jamais de refus de repas pour un solde négatif** (R-F20) : l'écran n'affiche qu'une alerte. Routes
//! d'`ent-api` : `/paiements/porte-monnaies*`, `/paiements/mon-porte-monnaie`. Le serveur décide de tout.

mod famille;
mod modele;

pub use famille::{PageMonPorteMonnaie, ADRESSE_MON_PORTE_MONNAIE};

use ent_types::paiements_porte_monnaie::{
    AnnulerMouvementBody, EleveSansPorteMonnaieDto, MouvementDto, OuvrirPorteMonnaieBody,
    PorteMonnaieDto, RechargeBody, TarifBody,
};
use ent_web_api::ApiError;
use ent_web_ui::{
    AccesRefuse, Alerte, Badge, Bouton, ChampTexte, Confirmation, EnTetePage, EtatVide, Niveau,
    Selection, Squelette, Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use crate::modules::finances::modele::{centimes_depuis_saisie, euros, MOYENS};
use crate::noyau::coquille::use_droits;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use modele::{libelle_mouvement, libelle_tarif, texte_etat, ton_etat, KINDS};

pub const ADRESSE_PORTE_MONNAIE: &str = "/web/porte-monnaie";

#[component]
pub fn PagePorteMonnaie() -> impl IntoView {
    let droits = use_droits();
    let ctx = session::use_session();
    view! {
        <Title text="Porte-monnaie de cantine"/>
        <EnTetePage
            surtitre="Comptabilité".to_string()
            titre="Porte-monnaie de cantine".to_string()
            sous_titre="Recharger, suivre les soldes et fixer le prix du repas. Aucun repas n'est jamais refusé pour un solde négatif.".to_string()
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
    let version = RwSignal::new(0u32);
    let foyer = RwSignal::new(String::new());
    let comptes = LocalResource::new(|| async { session::client().finances_comptes().await });
    view! {
        <Tarifs/>
        {move || match comptes.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement des comptes…"/> }.into_any(),
            Some(Err(ApiError::Interdit(_))) => view! { <AccesRefuse message="Les comptes payeurs sont réservés à la comptabilité."/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| comptes.refetch())/> }.into_any(),
            Some(Ok(l)) => {
                let mut foyers: Vec<(Uuid, String)> = Vec::new();
                for c in l {
                    if !foyers.iter().any(|f| f.0 == c.foyer_id) {
                        foyers.push((c.foyer_id, c.libelle_facturation));
                    }
                }
                foyers.sort_by_key(|f| f.1.to_lowercase());
                let options: Vec<(String, String)> = std::iter::once((String::new(), "Choisir le foyer…".to_string()))
                    .chain(foyers.iter().map(|f| (f.0.to_string(), f.1.clone())))
                    .collect();
                view! {
                    <section class="pile carte">
                        <Selection id="pm-foyer" libelle="Foyer payeur" valeur=foyer options=options/>
                    </section>
                    {move || Uuid::parse_str(&foyer.get()).ok().map(|f| view! { <Foyer foyer=f version=version/> })}
                }.into_any()
            }
        }}
    }
}

#[component]
fn Tarifs() -> impl IntoView {
    let kind = RwSignal::new("midi".to_string());
    let prix = RwSignal::new(String::new());
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let liste = LocalResource::new(move || {
        version.get();
        async { session::client().porte_monnaie_tarifs().await }
    });
    let enregistrer = Callback::new(move |_| {
        let tarif_centimes = match centimes_depuis_saisie(&prix.get_untracked()) {
            Ok(c) => c,
            Err(e) => return ecriture.erreur.set(Some(e)),
        };
        let b = TarifBody {
            kind: kind.get_untracked(),
            tarif_centimes,
        };
        ecriture.lancer(async move {
            let t = session::client().porte_monnaie_tarif_poser(&b).await?;
            Ok(format!(
                "Prix du repas ({}) : {}.",
                libelle_tarif(&t.kind),
                euros(t.tarif_centimes)
            ))
        });
    });
    view! {
        <section class="pile carte" aria-labelledby="pm-tarifs">
            <h2 id="pm-tarifs" class="vs-section-titre">"Prix du repas"</h2>
            {move || match liste.get() {
                None => view! { <Squelette lignes=1 libelle="Chargement des prix…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <p class="texte-attenue">"Aucun prix fixé : aucun repas n'est débité."</p> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul>{l.into_iter().map(|t| view! { <li>{format!("{} : {}", libelle_tarif(&t.kind), euros(t.tarif_centimes))}</li> }).collect_view()}</ul>
                }.into_any(),
            }}
            <form class="pile" on:submit=move |ev| { ev.prevent_default(); enregistrer.run(()); }>
                <Selection id="pm-kind" libelle="Type de service" valeur=kind
                    options=KINDS.iter().map(|(v, l)| (v.to_string(), l.to_string())).collect()/>
                <ChampTexte id="pm-prix" libelle="Prix du repas (0 : pas de débit)" valeur=prix inputmode="decimal" requis=true/>
                <Bouton variante=Variante::Secondaire soumettre=true en_cours=ecriture.en_cours>"Fixer le prix"</Bouton>
            </form>
            <RetourEcriture ecriture=ecriture/>
        </section>
    }
}

#[component]
fn Foyer(foyer: Uuid, version: RwSignal<u32>) -> impl IntoView {
    let liste = LocalResource::new(move || {
        version.get();
        async move { session::client().porte_monnaies(Some(foyer)).await }
    });
    let mouvements = RwSignal::new(None::<Uuid>);
    view! {
        <section class="pile carte" aria-labelledby="pm-liste">
            <h2 id="pm-liste" class="vs-section-titre">"Porte-monnaies du foyer"</h2>
            {move || match liste.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun porte-monnaie" message="Ouvrez-en un pour un enfant du foyer ci-dessous."/> }.into_any(),
                Some(Ok(l)) => view! {
                    <div class="tableau-defilant"><table>
                        <caption class="sr-only">"Porte-monnaies"</caption>
                        <thead><tr><th scope="col">"Élève"</th><th scope="col">"Solde"</th><th scope="col">"État"</th><th scope="col">"Actions"</th></tr></thead>
                        <tbody>{l.into_iter().map(|p| view! { <LignePm p=p mouvements=mouvements version=version/> }).collect_view()}</tbody>
                    </table></div>
                }.into_any(),
            }}
        </section>
        {move || mouvements.get().map(|id| view! { <Mouvements id=id version=version/> })}
        <Ouvrir foyer=foyer version=version/>
    }
}

#[component]
fn LignePm(
    p: PorteMonnaieDto,
    mouvements: RwSignal<Option<Uuid>>,
    version: RwSignal<u32>,
) -> impl IntoView {
    let id = p.id;
    let ouvert = RwSignal::new(false);
    view! {
        <tr>
            <th scope="row">{p.eleve_libelle.clone()}</th>
            <td>{euros(p.solde_centimes)}</td>
            <td><Badge libelle=texte_etat(p.etat).to_string() ton=ton_etat(p.etat)/></td>
            <td>
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouvert.update(|o| *o = !*o))>"Recharger…"</Bouton>
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| mouvements.set(Some(id)))>"Mouvements"</Bouton>
                {move || ouvert.get().then(|| view! { <FormRecharge id=id version=version ouvert=ouvert/> })}
            </td>
        </tr>
    }
}

#[component]
fn FormRecharge(id: Uuid, version: RwSignal<u32>, ouvert: RwSignal<bool>) -> impl IntoView {
    let moyen = RwSignal::new("cheque".to_string());
    let montant = RwSignal::new(String::new());
    let reference = RwSignal::new(String::new());
    let nonce = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| {
        nonce.update(|n| *n += 1);
        ouvert.set(false);
        version.update(|v| *v += 1);
    }));
    let envoyer = Callback::new(move |_| {
        let montant_centimes = match centimes_depuis_saisie(&montant.get_untracked()) {
            Ok(c) => c,
            Err(e) => return ecriture.erreur.set(Some(e)),
        };
        let r = reference.get_untracked();
        let b = RechargeBody {
            montant_centimes,
            moyen: moyen.get_untracked(),
            reference: (!r.trim().is_empty()).then_some(r),
            jour: None,
            cle_idempotence: Some(format!("{id}-{}", nonce.get_untracked())),
        };
        ecriture.lancer(async move {
            let m = session::client().porte_monnaie_recharger(id, &b).await?;
            Ok(format!(
                "Recharge {} de {} : solde {}.",
                m.numero,
                euros(m.montant_centimes),
                euros(m.solde_apres_centimes)
            ))
        });
    });
    view! {
        <form class="pile" on:submit=move |ev| { ev.prevent_default(); envoyer.run(()); }>
            <Selection id=format!("pm-rm-{id}") libelle="Moyen" valeur=moyen
                options=MOYENS.iter().map(|(v, l)| (v.to_string(), l.to_string())).collect()/>
            <ChampTexte id=format!("pm-rc-{id}") libelle="Montant rechargé" valeur=montant inputmode="decimal" requis=true/>
            <ChampTexte id=format!("pm-rr-{id}") libelle="Référence (n° de chèque, virement…)" valeur=reference/>
            <Bouton variante=Variante::Primaire soumettre=true en_cours=ecriture.en_cours>"Enregistrer la recharge"</Bouton>
            <RetourEcriture ecriture=ecriture/>
        </form>
    }
}

#[component]
fn Mouvements(id: Uuid, version: RwSignal<u32>) -> impl IntoView {
    let liste = LocalResource::new(move || {
        version.get();
        async move { session::client().porte_monnaie_mouvements(id).await }
    });
    let annuler = RwSignal::new(None::<Uuid>);
    view! {
        <section class="pile carte" aria-labelledby="pm-mvt">
            <h2 id="pm-mvt" class="vs-section-titre">"Mouvements"</h2>
            {move || match liste.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun mouvement" message="Rien n'a encore été rechargé ni débité."/> }.into_any(),
                Some(Ok(l)) => view! {
                    <div class="tableau-defilant"><table>
                        <caption class="sr-only">"Mouvements du porte-monnaie"</caption>
                        <thead><tr><th scope="col">"N°"</th><th scope="col">"Date"</th><th scope="col">"Nature"</th>
                            <th scope="col">"Montant"</th><th scope="col">"Solde après"</th><th scope="col">"Action"</th></tr></thead>
                        <tbody>{l.into_iter().map(|m| ligne_mouvement(m, annuler)).collect_view()}</tbody>
                    </table></div>
                }.into_any(),
            }}
            {move || annuler.get().map(|mvt| view! { <FormAnnulationMvt id=id mvt=mvt annuler=annuler version=version/> })}
        </section>
    }
}

fn ligne_mouvement(m: MouvementDto, annuler: RwSignal<Option<Uuid>>) -> impl IntoView {
    let mvt = m.id;
    let peut = m.nature == "recharge" && !m.annule;
    view! {
        <tr>
            <th scope="row">{m.numero.clone()}</th>
            <td>{m.jour.format("%d/%m/%Y").to_string()}</td>
            <td>{libelle_mouvement(&m)}</td>
            <td>{euros(m.montant_centimes)}</td>
            <td>{euros(m.solde_apres_centimes)}</td>
            <td>{peut.then(|| view! {
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| annuler.set(Some(mvt)))>"Annuler…"</Bouton>
            })}</td>
        </tr>
    }
}

#[component]
fn FormAnnulationMvt(
    id: Uuid,
    mvt: Uuid,
    annuler: RwSignal<Option<Uuid>>,
    version: RwSignal<u32>,
) -> impl IntoView {
    let motif = RwSignal::new(String::new());
    let confirmer = RwSignal::new(false);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| {
        annuler.set(None);
        version.update(|v| *v += 1);
    }));
    let envoyer = Callback::new(move |_| {
        let b = AnnulerMouvementBody {
            motif: motif.get_untracked(),
        };
        ecriture.lancer(async move {
            let m = session::client().porte_monnaie_annuler(id, mvt, &b).await?;
            Ok(format!(
                "Recharge annulée par la pièce {} : solde {}.",
                m.numero,
                euros(m.solde_apres_centimes)
            ))
        });
    });
    view! {
        <section class="pile" aria-label="Annuler une recharge">
            <h3>"Annuler une recharge"</h3>
            <p class="texte-attenue">"Une contre-passation motivée : rien n'est effacé. Refusée si le solde passerait sous le plancher."</p>
            <ChampTexte id="pm-ann-motif" libelle="Motif (5 caractères au moins)" valeur=motif requis=true/>
            <div class="rangee">
                <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| confirmer.set(true))>"Annuler cette recharge"</Bouton>
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| annuler.set(None))>"Renoncer"</Bouton>
            </div>
            <Confirmation ouvert=confirmer id="pm-ann-confirmer" titre="Annuler cette recharge ?"
                message="Une pièce d'annulation est émise ; le solde baisse du montant rechargé."
                libelle_confirmer="Annuler la recharge" danger=true on_confirmer=envoyer/>
            <RetourEcriture ecriture=ecriture/>
        </section>
    }
}

#[component]
fn Ouvrir(foyer: Uuid, version: RwSignal<u32>) -> impl IntoView {
    let eleve = RwSignal::new(String::new());
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let sans = LocalResource::new(move || {
        version.get();
        async move { session::client().porte_monnaie_eleves_sans(foyer).await }
    });
    let ouvrir = Callback::new(move |_| {
        let Ok(eleve_id) = Uuid::parse_str(&eleve.get_untracked()) else {
            return ecriture.erreur.set(Some("Choisissez l'élève.".into()));
        };
        let b = OuvrirPorteMonnaieBody {
            eleve_id,
            foyer_id: foyer,
            seuil_bas_centimes: None,
            plancher_centimes: None,
        };
        ecriture.lancer(async move {
            let p = session::client().porte_monnaie_ouvrir(&b).await?;
            Ok(format!("Porte-monnaie ouvert pour {}.", p.eleve_libelle))
        });
    });
    view! {
        <section class="pile carte" aria-labelledby="pm-ouvrir">
            <h2 id="pm-ouvrir" class="vs-section-titre">"Ouvrir un porte-monnaie"</h2>
            {move || match sans.get() {
                None => view! { <Squelette lignes=1 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! { <Alerte niveau=Niveau::Avertissement titre=format!("Élèves indisponibles : {e}")/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <p class="texte-attenue">"Tous les élèves de ce foyer ont déjà un porte-monnaie."</p> }.into_any(),
                Some(Ok(l)) => {
                    let options: Vec<(String, String)> = std::iter::once((String::new(), "Choisir l'élève…".to_string()))
                        .chain(l.into_iter().map(|e: EleveSansPorteMonnaieDto| (e.eleve_id.to_string(), e.eleve_libelle)))
                        .collect();
                    view! {
                        <form class="pile" on:submit=move |ev| { ev.prevent_default(); ouvrir.run(()); }>
                            <Selection id="pm-eleve" libelle="Élève" valeur=eleve options=options requis=true/>
                            <p class="texte-attenue">"Seuil d'alerte 5 € et plancher -10 € par défaut : le plancher n'est qu'une alerte, le repas est servi."</p>
                            <Bouton variante=Variante::Primaire soumettre=true en_cours=ecriture.en_cours>"Ouvrir"</Bouton>
                        </form>
                    }.into_any()
                }
            }}
            <RetourEcriture ecriture=ecriture/>
        </section>
    }
}
