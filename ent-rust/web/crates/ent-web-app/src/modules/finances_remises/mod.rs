//! Remises d'ordre (socle 24, F6) : `/web/comptabilite/remises`. Relire ce que les absences proposent, refuser avec un
//! motif, saisir une fermeture ou un stage pour une classe, régler le seuil d'émission.

use ent_web_api::types_finances::{
    PropositionRemiseDto, RefusRemiseBody, RemisePeriodeBody, SeuilEmissionDto,
};
use ent_web_ui::{
    AccesRefuse, Alerte, Bouton, ChampTexte, EnTetePage, EtatVide, Niveau, Squelette, Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;

use crate::modules::finances::modele::euros;
use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

pub const ADRESSE_REMISES: &str = "/web/comptabilite/remises";

/// Montant saisi en euros (« 5 », « 7,50 ») vers des centimes, entre 0 et 1 000 €.
fn centimes(saisie: &str) -> Option<i64> {
    let (e, d) = saisie
        .trim()
        .split_once([',', '.'])
        .unwrap_or((saisie.trim(), ""));
    if e.is_empty()
        || e.len() > 4
        || d.len() > 2
        || !e.chars().chain(d.chars()).all(|c| c.is_ascii_digit())
    {
        return None;
    }
    let c = e.parse::<i64>().ok()? * 100 + format!("{d:0<2}").parse::<i64>().ok()?;
    (c <= 100_000).then_some(c)
}

#[component]
pub fn PageRemises() -> impl IntoView {
    let moteur = use_droits_moteur();
    let ctx = session::use_session();
    view! {
        <Title text="Remises d'ordre"/>
        <EnTetePage
            surtitre="Comptabilité".to_string()
            titre="Remises d'ordre".to_string()
            sous_titre="Ce qui sera rendu aux familles pour les jours non pris, avant de l'émettre.".to_string()
        />
        {move || match ctx.moi.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| ctx.moi.refetch())/> }.into_any(),
            Some(Ok(_)) if !moteur.get().peut_lire_facturation() => view! { <AccesRefuse message="Cette page est réservée à la lecture de la facturation."/> }.into_any(),
            Some(Ok(_)) => view! { <Contenu/> }.into_any(),
        }}
        <p><a href="/web/comptabilite">"← Comptabilité"</a></p>
    }
}

#[component]
fn Contenu() -> impl IntoView {
    let liste = LocalResource::new(|| async { session::client().remises_proposees().await });
    let recharger = Callback::new(move |_| liste.refetch());
    view! {
        <Propositions liste=liste/>
        <Periode apres=recharger/>
        <Excedents/>
        <Seuil/>
    }
}

#[component]
fn Propositions(
    liste: LocalResource<Result<Vec<PropositionRemiseDto>, ent_web_api::ApiError>>,
) -> impl IntoView {
    let ecriture = Ecriture::nouveau(Callback::new(move |_| liste.refetch()));
    view! {
        <section class="fgc-section" aria-labelledby="rem-liste">
            <h2 id="rem-liste" class="vs-section-titre">"Préparées, pas encore émises"</h2>
            <p>"Les émettre se fait avec les autres pièces, dans la comptabilité. Un refus les retire et la période n'est plus proposée."</p>
            <RetourEcriture ecriture=ecriture/>
            {move || match liste.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucune remise" message="Rien n'attend d'être relu."/> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="pile">{l.into_iter().map(|p| view! { <Proposition p=p ecriture=ecriture/> }).collect_view()}</ul>
                }.into_any(),
            }}
        </section>
    }
}

#[component]
fn Proposition(p: PropositionRemiseDto, ecriture: Ecriture) -> impl IntoView {
    let motif = RwSignal::new(String::new());
    let id = format!("rem-motif-{}-{}", p.eleve_id.simple(), p.du);
    let pour = id.clone();
    let (eleve_id, du, au) = (p.eleve_id, p.du, p.au);
    view! {
        <li class="carte">
            <p>{format!("{} : du {} au {}, {}", p.eleve, p.du.format("%d/%m/%Y"), p.au.format("%d/%m/%Y"), euros(p.montant_centimes))}</p>
            <form on:submit=move |ev| {
                ev.prevent_default();
                let b = RefusRemiseBody { eleve_id, du, au, motif: motif.get_untracked() };
                ecriture.lancer(async move {
                    session::client().refuser_remise(&b).await?;
                    Ok("Remise refusée.".to_string())
                });
            }>
                <label class="ui-champ__libelle" for=pour>"Motif du refus"</label>
                <input id=id class="ui-champ__controle" type="text" prop:value=move || motif.get()
                    on:input=move |e| motif.set(event_target_value(&e))/>
                <Bouton variante=Variante::Secondaire soumettre=true>"Refuser"</Bouton>
            </form>
        </li>
    }
}

#[component]
fn Periode(apres: Callback<()>) -> impl IntoView {
    let du = RwSignal::new(String::new());
    let au = RwSignal::new(String::new());
    let motif = RwSignal::new(String::new());
    let classe = RwSignal::new(String::new());
    let ecriture = Ecriture::nouveau(apres);
    let envoyer = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let lire = |s: String| chrono::NaiveDate::parse_from_str(&s, "%Y-%m-%d").ok();
        let (Some(du), Some(au)) = (lire(du.get_untracked()), lire(au.get_untracked())) else {
            return ecriture.erreur.set(Some("Indiquez les deux dates.".into()));
        };
        let b = RemisePeriodeBody {
            du,
            au,
            motif: motif.get_untracked(),
            classe: Some(classe.get_untracked()),
            eleves: Vec::new(),
        };
        ecriture.lancer(async move {
            let r = session::client().remise_periode(&b).await?;
            Ok(format!(
                "{} élève(s) concerné(s), {} ligne(s) préparée(s).",
                r.eleves, r.lignes
            ))
        });
    };
    view! {
        <section class="fgc-section" aria-labelledby="rem-periode">
            <h2 id="rem-periode" class="vs-section-titre">"Fermeture, stage ou voyage"</h2>
            <form class="pile" on:submit=envoyer novalidate=true>
                <ChampTexte id="rem-classe" libelle="Classe" valeur=classe requis=true placeholder="3A"/>
                <label class="ui-champ__libelle" for="rem-du">"Du"</label>
                <input id="rem-du" class="ui-champ__controle" type="date" prop:value=move || du.get() on:input=move |e| du.set(event_target_value(&e))/>
                <label class="ui-champ__libelle" for="rem-au">"Au"</label>
                <input id="rem-au" class="ui-champ__controle" type="date" prop:value=move || au.get() on:input=move |e| au.set(event_target_value(&e))/>
                <ChampTexte id="rem-motif-periode" libelle="Motif (lu par la famille)" valeur=motif requis=true placeholder="Stage en entreprise"/>
                <RetourEcriture ecriture=ecriture/>
                <Bouton variante=Variante::Primaire soumettre=true en_cours=ecriture.en_cours>"Préparer les remises"</Bouton>
            </form>
        </section>
    }
}

#[component]
fn Excedents() -> impl IntoView {
    let annee = RwSignal::new(String::new());
    let lus = LocalResource::new(move || {
        let a = annee.get();
        async move {
            if a.len() == 9 {
                session::client().aides_excedents(&a).await
            } else {
                Ok(Vec::new())
            }
        }
    });
    view! {
        <section class="fgc-section" aria-labelledby="rem-aides">
            <h2 id="rem-aides" class="vs-section-titre">"Aides à reverser"</h2>
            <p>"Bourses qui dépassent la cantine et l'internat dus : le reste revient à la famille."</p>
            <ChampTexte id="rem-aides-annee" libelle="Année scolaire (2026-2027)" valeur=annee/>
            {move || match lus.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| lus.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <p>"Rien à reverser."</p> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul>{l.into_iter().map(|x| view! {
                        <li>{format!("{} : {} (accordé {}, déduit {})", x.eleve, euros(x.a_reverser_centimes), euros(x.accorde_centimes), euros(x.deduit_centimes))}</li>
                    }).collect_view()}</ul>
                }.into_any(),
            }}
        </section>
    }
}

#[component]
fn Seuil() -> impl IntoView {
    let saisie = RwSignal::new(String::new());
    let plafond = RwSignal::new(String::new());
    let releve = RwSignal::new(false);
    let lu = LocalResource::new(|| async { session::client().seuil_emission().await });
    Effect::new(move |_| {
        if let Some(Ok(s)) = lu.get() {
            saisie.set(format!(
                "{},{:02}",
                s.seuil_centimes / 100,
                s.seuil_centimes % 100
            ));
            plafond.set((s.plafond_reductions_bps / 100).to_string());
            releve.set(s.releve_non_payeur);
        }
    });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| lu.refetch()));
    view! {
        <section class="fgc-section" aria-labelledby="rem-seuil">
            <h2 id="rem-seuil" class="vs-section-titre">"Seuil d'émission et plafond des réductions"</h2>
            <p>"Une pièce faite seulement de consommations, sous ce montant, attend la suivante. Zéro : aucun seuil."</p>
            <form class="pile" on:submit=move |ev| {
                ev.prevent_default();
                let Some(c) = centimes(&saisie.get_untracked()) else {
                    return ecriture.erreur.set(Some("Montant entre 0 et 1 000 €.".into()));
                };
                let Some(pct) = plafond.get_untracked().trim().parse::<i32>().ok().filter(|p| (0..=100).contains(p)) else {
                    return ecriture.erreur.set(Some("Plafond entre 0 et 100 %.".into()));
                };
                let b = SeuilEmissionDto { seuil_centimes: c, plafond_reductions_bps: pct * 100,
                    releve_non_payeur: releve.get_untracked(),
                };
                ecriture.lancer(async move {
                    session::client().modifier_seuil_emission(&b).await?;
                    Ok("Réglages enregistrés.".to_string())
                });
            } novalidate=true>
                <ChampTexte id="rem-seuil-montant" libelle="Montant en euros" valeur=saisie/>
                <label class="ui-champ__libelle"><input type="checkbox" prop:checked=move || releve.get()
                    on:change=move |e| releve.set(event_target_checked(&e))/>" Montrer au parent qui ne paie pas un relevé informatif des frais de son enfant"</label>
                <ChampTexte id="rem-plafond" libelle="Réductions cumulées, au plus (% de la ligne ; 100 : aucun plafond)" valeur=plafond/>
                {move || lu.get().and_then(Result::err).map(|e| view! { <Alerte niveau=Niveau::Erreur titre=e.to_string()/> })}
                <RetourEcriture ecriture=ecriture/>
                <Bouton variante=Variante::Secondaire soumettre=true en_cours=ecriture.en_cours>"Enregistrer"</Bouton>
            </form>
        </section>
    }
}

#[cfg(test)]
mod tests {
    use super::centimes;

    #[test]
    fn montant_saisi() {
        assert_eq!(centimes("5"), Some(500));
        assert_eq!(centimes(" 7,5 "), Some(750));
        for faux in ["", "-1", "1001", "1,234", "abc"] {
            assert_eq!(centimes(faux), None, "{faux}");
        }
    }
}
